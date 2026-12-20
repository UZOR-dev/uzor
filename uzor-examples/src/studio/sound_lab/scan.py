"""Analyze one decoded 3..30 s stereo PCM16 window, without the reference corpus."""
import argparse
from fractions import Fraction
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))

import delivery
import layers
import speech
import tags
from fixtures import RATE, load, read_pcm
from sources import write_json


def coordinates(pts, time_base):
    if pts<0 or time_base<=0:
        raise ValueError("Expected a nonnegative source clock and a positive time base")
    sample = pts*time_base*RATE
    nearest = round(sample)
    return nearest,dict(pts=pts,timeBase=[time_base.numerator,time_base.denominator],
                        roundingErrorSamples=float(nearest-sample))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path,help="Sound model and output root")
    cli.add_argument("source",type=Path,help="48 kHz stereo WAV")
    cli.add_argument("out",type=Path,help="new output under the Sound root")
    cli.add_argument("--detector",required=True,type=Path,help="Train/chime.json")
    cli.add_argument("--pts",type=int,required=True,help="first decoded sample PTS on the source timeline")
    cli.add_argument("--time-base",type=Fraction,default=Fraction(1,RATE))
    cli.add_argument("--lang",choices=("ru","en"),help="optional offline text hypotheses")
    args = cli.parse_args()
    root,folder = args.root.resolve(),args.out.resolve()
    if folder==root or not folder.is_relative_to(root) or folder.exists():
        cli.error("Use a new folder below the Sound root")
    if folder.parts[len(root.parts)].lower() in {"sources","lib","models"}:
        cli.error("Choose an output outside model and source stores")
    origin,clock = coordinates(args.pts,args.time_base)
    models = root.parent/"InspectPeople/Models"
    index = layers.analyze(args.source,folder,origin,load(args.detector),models,
        layers.separator(root),dict(inputClock=clock,usage="review_only",detector=str(args.detector.resolve())))
    for row in index["tracks"]:
        if not row["voice"]:
            continue
        pcm = read_pcm(folder/row["file"])
        track = delivery.contour(pcm.mean(1)/32768.,origin)
        words = []
        if args.lang:
            model = root.parent/"InspectEvents/Ops"/("small" if args.lang=="ru" else "small.en")
            heard = speech.recognize((origin,pcm),model,args.lang,None)
            words = delivery.words(heard)
            row["asr"] = row["id"]+"-asr.json"
            write_json(folder/row["asr"],heard)
        cuts = [delivery.phrase(track,a,b,[w for w in words if w["source_samples"][0]<b and w["source_samples"][1]>a])
                for a,b in row["active"] if b-a>RATE*.14]
        row["features"] = row["id"]+"-delivery.json"
        write_json(folder/row["features"],dict(voice=row["id"],rate=RATE,sourceSample=origin,
                medianHz=track["medianHz"],phrases=cuts,uncertainty="hypotheses on an estimated layer"))
    write_json(folder/"map.json",index)
    tags.classify(root,folder.parent,[folder.name])


if __name__=="__main__":
    main()
