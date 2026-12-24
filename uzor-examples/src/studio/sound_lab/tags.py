"""Multi-label evidence on mixture and remainder. Scores never authorize a PCM cut."""
import csv
import numpy as np
import inspect_audio
from fixtures import read_pcm, load
from sources import write_json

GROUPS = {"spoken":[0,1,5], "laughter":[13,14,15], "sung":[24,29,30,249],
          "breath":[36], "claps":[58,62], "music":[132], "instruments":[133],
          "backgroundMusic":[262], "gameMusic":[267], "effects":[498],
          "alarmOrChime":[200,382,385,389,475], "noise":[279,507,508,514,515]}


def classify(root,base,cases=("with","without","Probe")):
    models = root.parent/"InspectPeople/Models"
    net = inspect_audio.session(models/"yamnet.onnx")
    with (models/"yamnet.csv").open(encoding="utf-8-sig") as file:
        labels = [r["display_name"] for r in csv.DictReader(file)]
    for case in cases:
        d = base/case
        idx = load(d/"map.json")
        groups = {k:[labels[i] for i in v] for k,v in GROUPS.items()}
        paths = {"input":idx["original"],"residual":d/"residual.wav"}
        if any(t["id"]=="repeat" for t in idx["tracks"]):
            paths["repeat"] = d/"repeat.wav"
        all_scores = {}
        for k,path in paths.items():
            raw = read_pcm(path)
            prob = net.run(None,{"waveform":inspect_audio.mono(raw)})[0]
            rows = []
            for j,scores in enumerate(prob):
                start = j*23040
                if start>=len(raw):
                    break
                score = {name:round(float(np.max(scores[indices])),5) for name,indices in GROUPS.items()}
                rows.append(dict(sourceSample=idx["sourceSample"]+start,endSample=idx["sourceSample"]+min(len(raw),start+46080),
                                 scores=score))
            all_scores[k] = rows
        write_json(d/"tags.json",dict(groups=groups,tracks=all_scores,
            evidence="YAMNet group maximum in each window, not a posterior on separated signals. Game origin unknown."))
        idx["tagScores"] = "tags.json"
        write_json(d/"map.json",idx)
