"""Produce a local set of directed studies. No reference footage is downloaded."""
import argparse
import json
from pathlib import Path
import subprocess as sp
import time
import wave
from flipbook import layer, bind


SHOTS = {
    "blue":   [4, 36, 76, 101, 125, 150, 203, 254, 292],
    "dust":   [3, 43, 69, 106, 130, 157, 202, 244, 282],
    "spring": [0, 51, 79, 104, 151, 185, 206, 250, 286],
    "cinder": [2, 33, 54, 88, 150, 165, 193, 258, 284],
    "nod":    [3, 46, 87, 130, 155, 169, 174, 232, 289],
    "glass":  [0, 37, 53, 103, 134, 153, 183, 221, 280],
}


def run(*a):
    start = time.perf_counter()
    p = sp.run(a, capture_output=True, stdin=sp.DEVNULL,
               creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
    if p.stderr:
        print(p.stderr.decode("utf8", "replace")[-1500:])
    if p.returncode:
        raise RuntimeError([a[0], p.returncode, p.stdout[-500:]])
    print(a[-1], round(time.perf_counter() - start, 2), flush=True)
    return p.stdout


def compose(bin, root, name, gif):
    path = root / name
    parts = root / ("instrument-" + name) if name == "nod" else path
    run(bin, "--compose", parts, name)
    if name == "nod":
        score = json.loads((parts / "score.json").read_bytes())
        cat = layer(gif, x=1091/1440, y=461/810, height=698/810, mirror=True, period=12.8, end=300, punch=True, key_black=True)
        path.mkdir()
        (path / "score.json").write_text(json.dumps(bind(score, cat)), encoding="utf-8")
    run(bin, "--score", path / "score.json", "--tracks", path / "Channels", "0", "300")
    if (path / "Channels/mix.wav").read_bytes() != (parts / "preview.wav").read_bytes():
        raise ValueError(f"{name} mix mismatch")
    for track in ("drums", "bass", "chords", "lead", "fx", "mix"):
        with wave.open(str(path / "Channels" / (track + ".wav")), "rb") as f:
            if (f.getnframes(), f.getframerate(), f.getnchannels()) != (480000, 48000, 2):
                raise ValueError(f"{name} {track} length mismatch")
            if not any(f.readframes(480000)):
                raise ValueError(f"{name} {track} is silent")


def board(bin, path, feed, frames, dest):
    story = dest.with_suffix(".json")
    story.write_text(json.dumps({"shots": [{"frame": f} for f in frames]}), encoding="utf-8")
    run(bin, "--score", path / "score.json", "--feed", feed, "--board", story, dest)
    pngs = sorted(dest.glob("*.png"))
    if len(pngs) != len(frames):
        raise ValueError("incomplete board")
    with (dest / "frames.txt").open("x", encoding="ascii") as f:
        for png in pngs:
            f.write("file '" + png.name + "'\n")
    run("ffmpeg", "-v", "error", "-f", "concat", "-i", dest / "frames.txt",
        "-vf", "scale=480:-1:flags=lanczos,tile=3x3:padding=3:color=0x17171a", "-frames:v", "1",
        "-q:v", "2", dest / "sheet.jpg")
    cover = {"blue":3, "spring":6, "nod":1, "cinder":2, "dust":7, "glass":3}.get(path.name,0)
    run("ffmpeg", "-v", "error", "-i", pngs[cover], "-vf", "scale=864:-1:flags=lanczos",
        "-frames:v", "1", "-q:v", "2", dest / "cover.jpg")


def render(bin, path, dest):
    run(bin, "--score", path / "score.json", "--feed", "stage", "--movie", dest, "0", "300")
    data = run("ffprobe", "-v", "error", "-show_entries",
               "stream=codec_type,width,height,sample_rate,nb_frames,duration", "-of", "json", dest / "studio.mp4")
    tracks = {t["codec_type"]: t for t in json.loads(data)["streams"]}
    video = tracks["video"]
    if (video["width"], video["height"], int(video["nb_frames"])) != (1440,810,300):
        raise ValueError(video)
    if int(tracks["audio"]["sample_rate"]) != 48000 or any(abs(float(t["duration"]) - 10) > .03 for t in tracks.values()):
        raise ValueError(tracks)
    (dest / "streams.json").write_bytes(data)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("bin", type=Path)
    cli.add_argument("root", type=Path)
    cli.add_argument("names", nargs="*", choices=[*SHOTS, "all"], default=["all"])
    cli.add_argument("--compose", action="store_true")
    cli.add_argument("--board", action="store_true")
    cli.add_argument("--movie", action="store_true")
    cli.add_argument("--gif", type=Path, help="local research plate M009.gif, required for nod")
    cli.add_argument("--suffix", default="")
    args = cli.parse_args()
    args.root.mkdir(exist_ok=True, parents=True)
    if not (args.compose or args.board or args.movie):
        cli.error("select --compose, --board or --movie")
    for n in SHOTS if "all" in args.names else args.names:
        p = args.root / n
        if args.compose:
            if n == "nod" and args.gif is None:
                cli.error("nod requires --gif")
            compose(args.bin, args.root, n, args.gif)
        if args.board:
            board(args.bin, p, "stage", SHOTS[n], p / ("Board" + args.suffix))
        if args.movie:
            render(args.bin, p, p / ("Film" + args.suffix))
