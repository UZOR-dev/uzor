"""Create one native sound project from a 3..30 s decoded stereo WAV."""
import argparse
from pathlib import Path
from desk import build
from fixtures import load
from isolation import Isolator, MODELS
from layers import analyze


def prepare():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source",type=Path)
    parser.add_argument("out",type=Path)
    parser.add_argument("--origin",type=int,default=0,help="first source sample at 48 kHz")
    parser.add_argument("--audio-models",type=Path,required=True)
    parser.add_argument("--sound-models",type=Path,required=True)
    parser.add_argument("--gestures",type=Path,required=True)
    parser.add_argument("--detector",type=Path,required=True)
    parser.add_argument("--asr-model",type=Path)
    parser.add_argument("--sound-bank",type=Path,help="local one-shot WAV directory")
    parser.add_argument("--lang",default="en")
    args = parser.parse_args()
    if args.origin<0 or args.origin>2**63-1:
        parser.error("invalid sample origin")
    if args.out.exists():
        parser.error("expected a new directory")
    book = load(args.gestures)
    if book.get("schema")!="uzor.sound.rhythm.v1":
        parser.error("expected a learned rhythm bank")
    detector = load(args.detector)
    net = Isolator(args.sound_models)
    info = dict(usage="review_only",detector=str(args.detector.resolve()),
                profiles=str(args.gestures.resolve()),models=MODELS)
    args.out.mkdir(parents=True,exist_ok=False)
    idx = analyze(args.source,args.out,args.origin,detector,args.audio_models,net,info)
    transcripts = {}
    if args.asr_model:
        from speech import recognize
        from sources import write_json
        from fixtures import read_pcm
        from delivery import words
        for row in idx["tracks"]:
            if row["voice"]:
                stream = (args.origin,read_pcm(args.out/row["file"]))
                result = recognize(stream,args.asr_model,args.lang,None)
                write_json(args.out/(row["id"]+".json"),result)
                transcripts[row["id"]] = words(result)
    build(args.out,book,idx,transcripts=transcripts,bank=args.sound_bank)


if __name__=="__main__":
    prepare()
