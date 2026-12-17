"""Turn a VOLTA 16 or PHASE 54 step log and five voices into an editable Studio session."""
from pathlib import Path
import argparse
import json
import numpy as np


LIME = "#CEFF35"
MIDNIGHT = "#090A10"
WHITE = "#F5F5EA"
FULL = [0, 0, 1, 1]


def show():
    layers = []

    def node(name, a, b, feed=None, rect=FULL, to=None, fx=None,
             pulse=None, depth=.05, paper=None, card=None):
        layer = dict(id=name, beats=[a, b], box=rect)
        for key, value in (("feed", feed), ("to", to), ("fx", fx),
                           ("pulse", pulse), ("paper", paper), ("card", card)):
            if value is not None:
                layer[key] = value
        if pulse:
            layer["depth"] = depth
        layers.append(layer)

    def title(name, a, b, main, top="", bottom="", ink=LIME, style="club", **kwargs):
        node(name, a, b, card=dict(title=main, top=top, bottom=bottom, ink=ink, style=style), **kwargs)

    def art(name, a, b, kind, *args, **kwargs):
        node(name, a, b, "desk/art/" + kind, *args, **kwargs)

    # The first four bars introduce the timbre, pulse and running sequencer.
    title("sleeve", 0, 4, "ACID", "UZOR     /     STUDIO", "VOLTA    16    •    G MINOR",
          rect=[.007, .13, .57, .74], to=[.019, .13, .57, .74])
    art("sculpture", 0, 4, "chrome", [.53, .02, .47, .96], [.49, 0, .51, 1])
    art("lines", 4, 8, "laser")
    title("rate", 4, 7.5, "160", "HARD TEK", "BEATS PER MINUTE", WHITE,
          rect=[.19, .145, .62, .71], to=[.08, .08, .84, .84], pulse="drums")
    title("tear", 7.5, 8, "160", ink=WHITE, rect=[.08, .08, .84, .84], fx="glitch")
    art("machine", 8, 15, "steps", [.047, .047, .906, .906], FULL)
    art("skip", 15, 16, "steps", fx="glitch")

    # Open the rack, then reveal where the notes and transients landed.
    art("back", 16, 20, "laser")
    node("meters", 16, 20, "desk/gallery/mix", [.035, .04, .494, .885], pulse="bass", depth=.033)
    node("filter", 16, 20, "desk/gallery/tone", [.55, .077, .425, .375])
    node("code", 16, 20, "desk/gallery/steps", [.55, .486, .425, .4])
    node("notes", 20, 24, "desk/analysis", [.022, .027, .956, .946], FULL)
    # During the break the grid dissolves into a depth plot. Each
    # foreground slot retains its own controls and pulse source.
    art("air", 24, 28, "terrain", [.02, .04, .51, .92], [.01, 0, .56, 1])
    title("drive", 24, 28, "FM", "MODULATION", "INDEX   /   RELEASE", WHITE,
          rect=[.575, .1, .385, .8])
    art("trace", 28, 31.5, "laser", fx="ascii")
    art("align", 28, 31.5, "orbit", [.306, .15, .388, .70], [.22, 0, .56, 1])
    # Half a beat of darkness at the intake, then a kick-led cut.
    art("tunnel", 32, 40, "laser")
    art("club", 32, 36, "chrome", [.33, .18, .34, .64], [.215, 0, .57, 1])
    art("left", 36, 39.5, "orbit", [.01, .09, .49, .85])
    art("right", 36, 39.5, "terrain", [.52, .12, .46, .78])
    art("shift", 39.5, 40, "steps", fx="glitch")
    # Live editors are the footage.
    node("scope", 40, 44, "desk/sample", [.03, .03, .94, .94], FULL)
    node("studio", 44, 48, "desk/gallery", FULL, [.03, .03, .94, .94])
    art("matrix", 48, 52, "laser", fx="ascii")
    art("alloy", 48, 52, "chrome", [.28, .10, .44, .80], [.09, .02, .52, .96])
    title("control", 50, 52, "DSP", "SIGNAL", "48 kHz", WHITE, rect=[.57, .17, .39, .66])
    art("rush", 52, 56, "laser")
    node("stack", 52, 56, "desk/gallery/steps", [.018, .055, .546, .45], pulse="drums", depth=.04)
    node("stack-fm", 52, 56, "desk/gallery/tone", [.018, .52, .546, .42], pulse="lead", depth=.06)
    art("operator", 52, 56, "orbit", [.535, .1, .46, .8])
    art("first", 56, 57, "orbit", [.22, 0, .56, 1])
    art("second", 57, 58, "chrome", [.22, 0, .56, 1])
    art("noise", 58, 59, "terrain", [.22, 0, .56, 1], fx="crush")
    art("finish", 59, 60, "steps", fx="glitch")
    title("brand", 60, 64, "UZOR", "S T U D I O", "VOLTA    16     /     160 BPM",
          rect=[.065, .065, .87, .87], to=[.125, .125, .75, .75])
    assert len(layers) <= 63
    return dict(paper=MIDNIGHT, children=layers)


def phase():
    # A calmer acid sleeve, neon-on-black oscillator graphics, drum-machine
    # close-ups and hard cuts. Each slot is an independent Studio feed.
    layers = []

    def add(name, a, b, view, box=FULL, to=None, **options):
        layer = dict(id=name, beats=[a, b], box=box, **options)
        if isinstance(view, str):
            layer["feed"] = "desk/" + view
        else:
            layer["card"] = view
        if to is not None:
            layer["to"] = to
        layers.append(layer)

    def title(word, top="", bottom="", color="#FFF540", style="club"):
        return dict(title=word, top=top, bottom=bottom, ink=color, style=style)

    add("phase", 0, 4, title("PHASE", "UZOR     /     STUDIO", "54    •    F # MINOR"),
        [.012, .11, .595, .78], [.034, .13, .57, .74])
    add("first", 0, 4, "art/orbit", [.545, .035, .455, .93], [.53, .0, .47, 1])
    add("osc", 4, 8, "gallery/field/art", [.0, .01, 1., .98])
    add("bpm", 4, 8, title("135", "ACID TECHNO", "BEATS PER MINUTE", WHITE),
        [.195, .16, .61, .68], [.155, .12, .69, .76], pulse="drums")
    add("seq", 8, 12, "art/steps", [.065, .065, .87, .87], FULL)
    add("history", 12, 16, "art/terrain", [.07, .02, .51, .96])
    add("dial", 12, 15.5, "art/orbit", [.55, .094, .42, .812])
    add("sign", 15.5, 16, "art/steps", fx="ascii")
    add("signal", 16, 20, "art/laser")
    add("desk", 16, 20, "gallery", [.075, .035, .85, .93], [.04, .02, .92, .96])
    add("midi", 20, 24, "analysis", FULL)
    add("break", 24, 27.5, "gallery/field/art", fx="ascii")
    add("roll", 24, 27.5, "art/chrome", [.29, .10, .42, .8], [.21, 0, .58, 1])
    add("return", 28, 36, "art/laser")
    add("bubble", 28, 31.5, title("ACID", "PHASE   /   54", "F#     •     303", WHITE),
        [.01, .1, .52, .8], pulse="drums")
    add("circle", 28, 31.5, "art/orbit", [.46, .06, .53, .94], [.43, 0., .57, 1])
    add("crackle", 31.5, 32, "art/orbit", [.43, 0., .57, 1], fx="glitch")
    add("silver", 32, 36, "art/chrome", [.01, .05, .48, .9], [.015, .07, .47, .86])
    add("left", 32, 36, "gallery/mix", [.49, .08, .5, .8], [.50, .14, .48, .72], pulse="bass", depth=.03)
    add("cut", 36, 40, "sample", FULL)
    add("circuit", 40, 44, "gallery/glyph/art")
    add("dots", 40, 44, "gallery/tone", [.13, .09, .74, .82], [.09, .055, .82, .89])
    add("night", 44, 48, "art/laser", fx="ascii")
    add("mid", 44, 48, "art/chrome", [.28, .12, .44, .76], [.216, 0, .568, 1])
    add("fill", 48, 50, "art/steps")
    add("pulse", 50, 51, "art/chrome", [.21, 0, .58, 1])
    add("glass", 51, 52, "art/chrome", [.21, 0, .58, 1], fx="glitch")
    add("out", 52, 54, title("UZOR", "S T U D I O", "PHASE    54      /      135 BPM"),
        [.11, .11, .78, .78], [.14, .14, .72, .72])
    return dict(paper="#08090B", children=layers)


def build(root):
    data = json.loads((root / "pattern.json").read_bytes())
    bpm = data["bpm"]
    length = data.get("durationSamples", data["samples"])
    step = lambda i: round(i * 48000 * 15 / bpm)
    pcm = [np.memmap(root / (name + ".wav"), mode="r", dtype="<f4", offset=44, shape=(data['samples'],2))
           for name in data["stems"]]
    keys = ("kick", "clap", "hat", "bell")
    events, grid = [], []
    notes = {(e["bar"] - 1) * 16 + e["step"]: e["midi"]
             for e in data["events"] if e["type"] == "acid"}
    for i, row in enumerate(data["bars"]):
        program = {k: "mask(" + row[k] + ")" for k in keys}
        if i == 0:
            initial = program
        else:
            events.extend(dict(action="pattern", beat=4*i, key=k, value=program[k]) for k in keys)
        for j in range(16):
            n = 16*i+j
            first, end = step(n), min(step(n+1), length)
            if first >= end:
                continue
            grid.append(dict(sample=first, pitch=notes.get(n),
                             levels=[round(float(np.sqrt(np.mean(x[first:end]**2))), 6) for x in pcm],
                             velocity=[".xX".index(row[k][j]) for k in keys]))
    attacks = sorted(set(e["sample"] for e in data["events"] if e["type"] in
                         {"kick", "clap", "hat", "acid", "snare", "stab", "rim"}))
    score = dict(version=1, title=data["title"], bpm=bpm, bars=len(data["bars"]), fps=30,
                rowLabels=["KICK", "CLAP", "HAT", "ACID"],
                desk=dict(ripple=True, start="desk/analysis", channel=3, voice=3),
                performance=dict(program=initial, events=events, objects=[]),
                transcription=dict(method="authored", sourceSamples=length,
                                   steps=grid, attacks=attacks), stage=show() if bpm == 160 else phase())
    if length != data["samples"]:
        score["durationSamples"] = length
    return score


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder", type=Path)
    folder = cli.parse_args().folder
    result = build(folder)
    with (folder / "score.json").open("x", encoding="utf-8") as dest:
        json.dump(result, dest, ensure_ascii=False, indent=2)
