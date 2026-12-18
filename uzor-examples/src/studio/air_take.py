"""Direct a PIT RADIO performance through Uzor Dev, then print it in Studio.

The host has no window or audio device. Step to the grid by frame, record
the operator's actual changes, then render the continuous programme with
the same score. No desktop, webcam or media file is used as input.
"""
import argparse
import base64
import json
from pathlib import Path
import subprocess as sp
import time
import zipfile

# Sixteenth index, programme control. A short lead-in precedes the first key.
# Strike early enough for the next grid onset, just like playing by hand.
CUES = [
    (8, "air/pad/3"), (11, "air/pad/1"), (16, "air/pad/0"),
    (19, "air/pad/3"), (22, "air/pad/4"), (26, "air/take/wall"),
    (30, "air/pad/2"), (40, "air/pad/5"), (45, "air/take/pads"),
    (51, "air/take/host"), (63, "air/take/ride"),
    (69, "ride/left"), (93, "ride/right"), (104, "air/pad/3"),
    (119, "air/take/wall"), (126, "ride/centre"), (134, "air/take/ride"),
    (153, "air/take/host"), (161, "air/take/wall"),
]
FLAGS = dict(creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))


def save(file, value):
    with file.open("x", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, indent=2)


def perform(studio, dev, out, talent=None):
    out.mkdir()
    source = out / "Source"
    result = sp.run([studio, "--compose", source, "onair"], stdin=sp.DEVNULL,
                    capture_output=True, check=True, **FLAGS)
    meta = json.loads(result.stdout)
    save(out / "receipt.json", meta)
    score = json.loads((source / "score.json").read_bytes())
    # Reproject the saved actions on the final layout using Framework cursors.
    score["air"]["pointer"] = True
    # Keep peaks below full scale on the isolated 16-bit drum and FX prints.
    score["mix"] = {"drums": 0.79, "fx": 0.77, "bass": 0.88}
    score["rides"] = {"lead": [[0, 1], [43.2, 1], [43.93, 0]]}
    if talent:
        talent.prepare(score)
    src = out / "input.json"
    save(src, score)
    take = out / "Operator"
    shots = out / "Dev"
    shots.mkdir()
    fps, frames = score["fps"], meta["frames"]
    tick = 15.0 / score["bpm"]
    marks = []
    with (out / "host.log").open("xb") as log:
        proc = sp.Popen([studio, "--score", src, "--feed", "stage", "--dev",
                         "--headless", "--take", take],
                        stdin=sp.DEVNULL, stdout=log, stderr=log, **FLAGS)
        route = [dev, "--app", "uzor-studio", "--pid", str(proc.pid)]

        def rpc(method, **params):
            # Reads have no side effects. An edit is issued exactly once.
            for attempt in range(4):
                try:
                    return request(method, **params)
                except RuntimeError as err:
                    if method == "app-command" or "timeout" not in str(err) or attempt==3:
                        raise
                    time.sleep(.2)

        def request(method, **params):
            argv = [*route, method, json.dumps(params, separators=(",", ":"))]
            r = sp.run(argv, stdin=sp.DEVNULL, **FLAGS, capture_output=True, timeout=30)
            if r.returncode or not r.stdout:
                raise RuntimeError(str((method, r.stderr[:280], r.stdout[:260])))
            value = json.loads(r.stdout)
            if not value["ok"]:
                raise RuntimeError(str(value)[:400])
            return value["result"]

        rev = 0

        def command(key, value=None, feed="stage"):
            nonlocal rev
            item = dict(id="studio/" + key, revision=rev)
            if feed:
                item["feed"] = feed
            if value is not None:
                item["value"] = value
            try:
                result = rpc("app-command", cmd=item)
            except RuntimeError as err:
                if "timeout" not in str(err):
                    raise
                # A PNG checkpoint may finish after the RPC deadline. Reconcile
                # by exact revision and receipt, never replay a pad blindly.
                path = take / f"{rev+1:05}.json"
                for _ in range(160):
                    if path.exists() and (take / f"{rev+1:05}.score.json").is_file():
                        break
                    time.sleep(.15)
                current = rpc("studio-air")
                if current["revision"]!=rev+1:
                    raise
                result = json.loads(path.read_bytes())
                if result["last"] != item["id"]:
                    raise ValueError("Unexpected checkpoint")
                if key=="record" and value is False:
                    with zipfile.ZipFile(take / f"studio-{rev+1:05}.zip") as z:
                        result["capture"] = {"last": [Path(z.filename).name, len(json.loads(z.read("frames.json")))]}
            if "captureError" in result:
                raise RuntimeError(result["captureError"])
            rev += 1
            if rev != result["revision"]:
                raise RuntimeError("Lost revision")
            marks.append(dict(cmd=item, frame=result["frame"], sample=result["sample"], revision=rev))
            print(key, result["frame"], result["sample"], flush=True)
            return result

        try:
            for _ in range(60):
                if proc.poll() is not None:
                    raise RuntimeError("Studio exited before its first frame")
                try:
                    initial = rpc("studio-air")
                    if initial["frame"] or initial["revision"]:
                        raise ValueError("Expected an untouched performance")
                    break
                except RuntimeError:
                    time.sleep(0.25)
            else:
                raise RuntimeError("No Studio control port")
            controls = rpc("studio-controls", feed="stage")
            save(out / "controls.json", controls)
            ids = {x["id"] for x in controls["controls"]}
            if not all("studio/" + key in ids for _, key in CUES):
                raise ValueError("Missing performance control")
            # The editor and the output are distinct children of one host.
            command("record", True, None)
            events = [(round((step - (0.50 if "/pad/" in key else 0)) * tick * fps), step, key) for step, key in CUES]
            if talent:
                events = talent.direct(events, fps, frames)
            first_revision = rev
            for frame, step, key in events:
                if talent and rev - first_revision >= 23:
                    # Roll the operator archive before the PNG capture budget.
                    command("record", False, None)
                    command("record", True, None)
                    first_revision = rev
                if isinstance(key, dict):
                    talent.pose(command, rpc, shots, frame, key)
                    continue
                command("seek", frame, "desk/air/window")
                row = command(key, feed="desk/air/input" if talent and frame < 54 and "/pad/" in key else "stage")
                if row["frame"] != frame:
                    raise RuntimeError("Transport moved during an edit")
                if key == "air/take/wall":
                    save(shots / f"screen-{step}.json", rpc("studio-controls", feed="stage"))
                # Ask the host for both sides of the simulated window.
                if step in (30, 126):
                    for tag, feed in [("programme", "stage"), ("window", "desk/air/window")]:
                        picture = rpc("studio-frame", feed=feed, format="png")
                        if picture["sample"] != row["sample"]:
                            raise RuntimeError("Feed clock mismatch")
                        with (shots / f"{frame}-{tag}.png").open("xb") as file:
                            file.write(base64.b64decode(picture["base64"], validate=True))
            command("seek", frames - 1, "desk/air/window")
            end = command("record", False, None)
            state = rpc("studio-air")
            if state["playing"] or state["frame"] != frames - 1:
                raise RuntimeError("Playback did not reach the out point")
            save(out / "state.json", state)
            save(out / "actions.json", marks)
            # Use the project Studio captured. Never patch events after the fact.
            name, count = end["capture"]["last"]
            with zipfile.ZipFile(take / name) as archive:
                rows = json.loads(archive.read("frames.json"))
                if not rows or len(rows) != count or archive.testzip():
                    raise RuntimeError("Invalid operator take")
                project = json.loads(archive.read("score.json"))
                if project["air"] != state["air"] or project["steering"] != state["steering"]:
                    raise RuntimeError("Different operator and programme states")
                if talent:
                    talent.verify(project, state, rpc, out)
                save(out / "score.json", project)
            print("gates", state["ride"]["hits"], "operator images", count, flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=12)
    printed = [studio, "--score", out / "score.json", "--feed", "stage"]
    opts = dict(check=True, stdin=sp.DEVNULL, **FLAGS)
    sp.run([*printed, "--tracks", out / "Tracks", "0", str(frames)], **opts)
    with zipfile.ZipFile(take / name) as archive:
        if archive.read("mix.wav") != (out / "Tracks/mix.wav").read_bytes():
            raise RuntimeError("Full mix differs from the take")
    # Include every switch, settled shot, played cue and gate impact.
    points = {0, frames - 1}
    for event in marks:
        if event["cmd"]["id"] != "studio/seek" and not event["cmd"]["id"].startswith("studio/avatar/"):
            points.add(event["frame"])
            points.add(min(frames - 1, event["frame"] + 6))
    for gate in state["ride"]["gates"]:
        points.add((gate["sample"]*fps + 47999)//48000)
    story = out / "story.json"
    save(story, {"shots": [{"frame": f} for f in sorted(points)]})
    sp.run([*printed, "--board", story, out / "Board"], **opts)
    proof = json.loads((out / "Board/proof.json").read_bytes())
    if [shot["frame"] for shot in proof["shots"]] != sorted(points):
        raise RuntimeError("Incomplete storyboard")
    return printed, frames


def print_movie(printed, frames, out):
    sp.run([*printed, "--movie", out / "Programme", "0", str(frames)], check=True,
           stdin=sp.DEVNULL, **FLAGS)
    movie = out / "Programme/studio.mp4"
    check = sp.check_output(["ffprobe", "-v", "error", "-show_entries",
        "stream=codec_name,nb_frames,duration", "-of", "json", movie], stdin=sp.DEVNULL, **FLAGS)
    streams = json.loads(check)["streams"]
    if len(streams) != 2 or int(streams[0]["nb_frames"]) != frames or streams[1]["codec_name"] != "aac":
        raise RuntimeError("Incomplete programme")
    if (out / "Programme/mix.wav").read_bytes() != (out / "Tracks/mix.wav").read_bytes():
        raise RuntimeError("Movie soundtrack differs from the take")
    save(out / "streams.json", streams)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("studio", type=Path)
    cli.add_argument("dev", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--movie", action="store_true", help="encode the stage with Studio's movie export")
    args = cli.parse_args()
    output = args.output.resolve()
    programme, frames = perform(args.studio, args.dev, output)
    if args.movie:
        print_movie(programme, frames, output)
