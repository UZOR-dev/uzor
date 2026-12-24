"""Run or resume an offline Uzor Sound experiment with locally provisioned assets."""
import argparse
import importlib.metadata
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))

import numpy as np
import alerts
import delivery
import fixtures
import layers
import metrics
import review
import tags
import morph
import sources
import speech
from fixtures import RATE, load, read_pcm, write_pcm
from sources import digest, write_json

SAMPLES = ("with","without","Probe")
CLIPS = ("Probe","VoicesStudy","DialogueFinal")


def unmix(root,base):
    people = root.parent/"InspectPeople"
    net = layers.separator(root)
    detector = load(base/"Train/chime.json")
    for key in SAMPLES:
        if key=="Probe":
            path = people/key/"mix.wav"
            data = load(path.parent/"report.json")
            src = dict(usage="review_only",url=data["source"]["link"],localPts=0,localTimeBase=[1,RATE])
            first = round(data["window"]["start_s"]*RATE)
        else:
            path = base/"Reference"/(key+".wav")
            first = 0
            src = dict(usage="test_only",sources="../Reference/truth.json")
        layers.analyze(path,base/key,first,detector,people/"Models",net,src)
    metrics.evaluate(base)


def measure_speech(root,base):
    out = base/"Speech"
    out.mkdir(exist_ok=True,parents=True)
    def asr(name,path,lang="en",start=0,isolated=False):
        if isolated:
            x = fixtures.mono_file(path)
            pcm = np.column_stack([x,x])*32768
        else:
            pcm = read_pcm(path)
        model = root.parent/"InspectEvents/Ops"/("small" if lang=="ru" else "small.en")
        response = speech.recognize((start,pcm),model,lang,None)
        write_json(out/(name+".json"),response)
        return response
    asr("ru",root/"Sources/fleurs/10479628937192443242.wav","ru",isolated=True)
    asr("en",root/"Sources/vctk/p282_003.flac",isolated=True)
    asr("VOD",root.parent/"InspectPeople/Probe/mix.wav",start=load(base/"Probe/map.json")["sourceSample"])
    asr("mix",base/"Reference/with.wav")
    scores = delivery.delivery(root,out)
    result = dict(after=delivery.wer(scores["ru"]["words"]["reference"],asr("after",out/"after.wav","ru")))
    for k,name in [("A","speaker_1"),("B","candidate_1")]:
        ref = load(base/"Reference/truth.json")["voices"][k]["record"]
        result[k] = delivery.wer(ref["text"],asr(name,base/"with"/(name+".wav")))
    write_json(out/"word-check.json",result)


def export_packet(index,source,directory,start,frames=480):
    # A Dev client may send this object directly as studio-sound parameters.
    def raw(path):
        return review.encode(read_pcm(path)[start:start+frames])
    return dict(kind="packet",rate=RATE,sourceSample=index["sourceSample"]+start,frames=frames,
        original=raw(source),bypass=False,layers=[
            dict(id=r["id"],gainDb=0,solo=False,mute=False,pcm=raw(directory/r["file"])) for r in index["tracks"]])


def handoff(base,key):
    folder = base/key
    idx = load(folder/"map.json")
    source = Path(idx["original"])
    mix = read_pcm(source)
    parts = {}
    for track in idx["tracks"]:
        name = track["id"]
        y = read_pcm(folder/track["file"])
        parts[name] = y
        if not track["voice"]:
            continue
        mid = y.mean(1)/32768.
        first = idx["sourceSample"]
        words = []
        if key=="with":
            words = delivery.words(load(base/"Speech"/(name+".json")))
        analysis = delivery.contour(mid,first)
        entries = [delivery.phrase(analysis,a,b,[
            w for w in words if w["source_samples"][0]<b and w["source_samples"][1]>a])
            for a,b in track["active"] if b-a>RATE*.14]
        track["features"] = name+"-delivery.json"
        write_json(folder/track["features"],dict(voice=name,rate=RATE,sourceSample=first,
            method="activity spans on estimated layer, uncertain during overlap",medianHz=analysis["medianHz"],
            phrases=entries))
    if not np.array_equal(sum(parts.values()),mix):
        raise ValueError("Reassembly mismatch")
    idx["modelCard"] = "../models.json"
    idx["sourceWords"] = {"with":"../Speech/mix.json","Probe":"../Speech/VOD.json"}.get(key)
    write_json(folder/"map.json",idx)
    if key=="with":
        write_json(folder/"packet.json",export_packet(idx,source,folder,round(5.41*RATE)))
        muted = mix-parts["alert"]
        write_pcm(folder/"muted.wav",muted)
        write_json(folder/"mute-recipe.json",dict(version=1,id=key,rate=RATE,sha256=idx["sha256"],
                   sourceSample=0,endSample=len(mix),bypass=False,layers=[
                   dict(id=k,mute=k=="alert",solo=False,gainDb=0) for k in parts]))
        error = muted-read_pcm(base/"Reference/without.wav")
        write_json(folder/"muted.json",dict(mute="alert",peakError=int(abs(error).max()),
                   errorRmsDbfs=round(float(20*np.log10(1e-12+np.sqrt(np.mean((error/32768.)**2)))),3),
                   comparedTo="../Reference/without.wav"))
    elif key=="Probe":
        # Analysis is on the full excerpt. A short in-place solo comparison is
        # useful to hear boundary mistakes without seeking a second time.
        a,b = int(10.9*RATE),int(14.7*RATE)
        gap = np.zeros((int(.32*RATE),2),np.int32)
        write_pcm(folder/"ab.wav",np.vstack([mix[a:b],gap,parts["speaker_1"][a:b],gap,parts["speaker_2"][a:b]]))
        write_json(folder/"ab.json",dict(sourceSample=idx['sourceSample']+a,endSample=idx['sourceSample']+b,order=["original","speaker_1","speaker_2"],
                                        gapFrames=len(gap),usage="review_only"))


def audit_vods(root,base):
    rows = []
    for key in CLIPS:
        folder = root.parent/"InspectPeople"/key
        old = load(folder/"audio-index.json")
        path = folder/"mix.wav"
        x = read_pcm(path)
        if old["samples"]!=len(x) or old["rate"]!=RATE:
            raise ValueError("Source clock mismatch")
        start = old["sourceSample"]
        detects = alerts.detect(x.mean(1)/32768.,load(base/"Train/chime.json"))
        for r in detects:
            r["sourceSample"] = start+r.pop("start")
            r["endSample"] = start+r.pop("end")
        row = dict(id=key,rate=RATE,sourceSample=start,endSample=start+len(x),source=str(path),
            sha256=digest(path.read_bytes()),use="review_only",rawMixDetections=detects,
            oldIndexUsedOnlyForClock=True,stereoCorrelation=float(np.corrcoef(x.T)[0,1]))
        rows.append(row)
    write_json(base/"generalization.json",rows)


def model_cards(root,base):
    models = root.parent/"InspectPeople/Models"
    ops = root.parent/"InspectEvents/Ops"
    cards = []
    for name,license,role in (
        ("seg.onnx","upstream pyannote/segmentation-3.0 MIT, conversion grant unspecified","segmentation"),
        ("speaker.onnx","CC BY 4.0, WeSpeaker / ONNX Community","speaker embeddings"),
        ("yamnet.onnx","Apache-2.0, zeropointnine / TensorFlow","sound tags"),
        ("yamnet.csv","see YAMNet class map","class order")):
        card = load(models/(name+".json"))
        if digest((models/name).read_bytes())!=card["sha256"]:
            raise ValueError(f"{name} fingerprint changed")
        cards.append(dict(card,file=str(models/name),license=license,role=role))
    for model in ["small","small.en"]:
        origin = load(ops/model/"origin.json")
        cards.append(dict(source="https://huggingface.co/"+origin["model"],revision=origin["revision"],
                          file=str(ops/model),sha256=digest((ops/model/"model.bin").read_bytes()),
                          license="MIT, OpenAI / Systran",role="word alignment and ASR"))
    cards.append(dict(source="https://huggingface.co/codebucketsolutions/sepformer-whamr16k-onnx",
        revision=sources.SEP,file=str(root/"Models/sepformer.onnx"),sha256=sources.SEP_HASH,
        upstream="speechbrain/sepformer-whamr16k@21a5b500c6f52fddc387c5d9e5fb13ffd6f039c5",
        role="two speakers at 16 kHz",license="Apache-2.0 graph. WSJ0/WHAM! training data have separate restrictions.",
        limitations="no clean target on VOD, similar voices, attenuation of unvoiced consonants, local permutation"))
    cards.append(dict(source="alerts.py",file="Train/chime.json",sha256=digest((base/"Train/chime.json").read_bytes()),
        role="rising two-tone probability per 10 ms start, fixed 360 ms support",license="internal experiment",
        training="VCTK mic2, synthetic tones, loops and noise. Group by speaker before slicing.",
        limitations="uncalibrated, narrow family only, speech false positives",evaluation="Train/events.json"))
    versions = {k:importlib.metadata.version(k) for k in (
        "numpy","scipy","praat-parselmouth","onnxruntime","faster-whisper","ctranslate2","tokenizers")}
    write_json(base/"models.json",dict(cards=cards,dependencies=versions,python=sys.version,
        use="local research, no redistribution of models or recordings",praat="GPL-3.0-or-later, offline analysis only",
        inference="CPU, no VOD training",errors="metrics.json, Speech/scores.json, generalization.json"))


def manifest(root,base):
    results = {}
    for key in SAMPLES:
        directory = base/key
        idx = load(directory/"map.json")
        results[key] = dict(map=key+"/map.json",source=idx["original"],sha256=idx["sha256"],
            samples=[idx["sourceSample"],idx["endSample"]],tracks=[key+"/"+r["file"] for r in idx["tracks"]])
    attribution = [
        dict(title="CSTR VCTK Corpus 0.92",authors="Junichi Yamagishi, Christophe Veaux, Kirsten MacDonald",
             source="https://doi.org/10.7488/ds/2645",mirror="https://huggingface.co/datasets/thelarryproject/vctk",
             revision=sources.VCTK,index=str(root/"Sources/vctk/files.json"),license="https://creativecommons.org/licenses/by/4.0/",
             changes="mic2 decoded, level adjusted and mixed, synthetic effects, analytical estimates"),
        dict(title="FLEURS ru_ru",authors="Alexis Conneau et al., Google",source="https://huggingface.co/datasets/google/fleurs",
             revision=sources.FLEURS,index=str(root/"Sources/fleurs/files.json"),license="https://creativecommons.org/licenses/by/4.0/",
             changes="resampled, pitch and accent editing. Evaluation only, no attributed new words."),
        dict(title="Local public VOD windows",source="generalization.json",usage="review only, no training or redistribution")]
    write_json(base/"index.json",dict(schema="uzor.sound.study.v1",rate=RATE,timeBase=[1,RATE],interval="[a,b)",
        recordings=results,attribution=attribution,modelCards="models.json",reference="Reference/truth.json",
        alerts="Train/events.json",metrics="metrics.json",preview="Listen.html",catalog="catalog.json",
        change="Speech/edit.json",timing="Speech/timing.json" if (base/"Speech/timing.json").exists() else None,
        before="Speech/before.wav",after="Speech/after.wav",timbre="Speech/morph.json",contours=["Speech/ru-phrase.json","Speech/en-phrase.json",
        "Speech/after-phrase.json"],voiceQuality=["Speech/scores.json","Speech/word-check.json"],
        controls=["with/packet.json","with/muted.json","with/mute-recipe.json"],mistakes="generalization.json",
        notes="Event confidence does not establish a payment, role, identity or emotion."))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("out",type=Path)
    cli.add_argument("--stage",choices=["prepare","unmix","speech","stream","package","all"],default="all")
    cli.add_argument("--binaries",type=Path)
    args = cli.parse_args()
    root,base = args.root.resolve(),args.out.resolve()
    if not base.is_relative_to(root) or base==root or base.parts[len(root.parts)].lower() in ("sources","models","lib"):
        cli.error("Use a new study directory inside the sound workspace")
    if args.stage in ("all","prepare"):
        if base.exists():
            cli.error("Choose a new study folder, or resume a single stage")
        fixtures.control(root,base/"Reference")
        alerts.fit(root,base/"Train")
    if args.stage in ("all","unmix"):
        unmix(root,base)
    if args.stage in ("all","speech"):
        measure_speech(root,base)
        morph.morph(root,base)
    if args.stage=="stream" and not args.binaries:
        cli.error("Supply the local Studio run directory")
    if args.stage in ("all","stream") and args.binaries:
        import stream
        stream.run(args.binaries,base/"Speech",base/"Speech/before.wav")
    if args.stage in ("all","package"):
        for key in SAMPLES:
            handoff(base,key)
        audit_vods(root,base)
        tags.classify(root,base)
        model_cards(root,base)
        review.review(root,base)
        manifest(root,base)


if __name__=="__main__":
    main()
