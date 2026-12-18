"""Direct a local simulated VTuber call in the VOLT RUN performance."""
import argparse
import base64
import wave
from pathlib import Path
from air_take import perform, print_movie, save


class Echo:
    def __init__(self, path):
        self.voice = path

    def prepare(self, score):
        with wave.open(str(self.voice), "rb") as wav:
            if (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) != (24000, 1, 2):
                raise ValueError("Provide a mono 24 kHz PCM16 WAV")
            data = wav.readframes(wav.getnframes())
        score["avatar"] = {"events": [], "pcm24": base64.b64encode(data).decode("ascii")}

    def direct(self, events, fps, frames):
        if (fps, frames) != (30, 455):
            raise ValueError("Expected the 30 fps onair composition")
        poses = {
            0: {"gesture/wave": None, "smile": .94, "brow": .8, "roll": .36},
            11: {"look-x": .63, "yaw": .60},
            23: {"camera/portrait": None, "roll": .55, "brow": .55, "pitch": .35},
            30: {"pitch": .6, "yaw": .41, "look-x": .45},
            40: {"blink-r": 1, "smile": .96},
            45: {"blink-r": 0, "look-x": .16, "look-y": .28},
            54: {"camera/side": None, "yaw": .49, "brow": .67},
            70: {"gesture/point": None, "pitch": .43, "yaw": .37},
            100: {"camera/front": None, "look-x": .54, "look-y": .48, "roll": .42},
            128: {"gesture/peace": None, "smile": 1, "yaw": .56, "brow": .85, "pitch": .57},
            152: {"yaw": .38, "roll": .6, "look-x": .1, "look-y": .64},
            168: {"camera/front": None, "gesture/rest": None, "smile": .22},
            198: {"gesture/point": None, "pitch": .36, "roll": .48, "brow": .25},
            230: {"smile": .69, "pitch": .48, "brow": .62},
            265: {"camera/wide": None, "look-x": .83, "yaw": .72, "roll": .34},
            289: {"look-x": .62, "pitch": .57, "smile": .36},
            310: {"camera/side": None, "yaw": .53, "brow": .46},
            353: {"camera/front": None, "gesture/wave": None, "yaw": .35, "look-x": .32, "smile": .82},
            380: {"yaw": .55, "look-x": .46, "roll": .39, "pitch": .46},
            396: {"camera/wide": None, "gesture/peace": None, "smile": .99, "roll": .6, "brow": .89},
            419: {"camera/front": None, "blink-l": 1, "pitch": .57, "yaw": .5},
            425: {"blink-l": 0, "roll": .43, "look-y": .45},
            447: {"pitch": .47, "gesture/rest": None}
        }
        # The call occupies the opening. Keep playing the pad desk off air.
        events = [(f, step, key) for f, step, key in events if f < 391]
        events += [(0, -1, "air/take/call"), (54, -1, "air/take/pads"), (395, -1, "air/take/call")]
        events += [(f, -2, change) for f, change in poses.items()]
        return sorted(events, key=lambda e: (e[0], e[1]))

    def pose(self, command, rpc, shots, frame, change):
        command("seek", frame, "desk/avatar")
        for control, value in change.items():
            command("avatar/" + control, value, "desk/avatar")
        pose = rpc("studio-avatar")
        if pose["frame"] != frame or not pose["voice"]:
            raise RuntimeError("Performer and transport disagree")
        save(shots / f"pose-{frame}.json", pose)
        if frame in (11, 40, 100, 419):
            image = rpc("studio-frame", feed="desk/avatar", format="png")
            (shots / f"desk-{frame}.png").write_bytes(base64.b64decode(image["base64"], validate=True))

    def verify(self, project, state, rpc, out):
        pose = rpc("studio-avatar")
        if project["avatar"]["events"] != pose["events"] or state["ride"]["hits"] != 3:
            raise RuntimeError("Mismatch in recorded performance")
        save(out / "rig.json", pose)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for key in ("studio", "dev", "output", "voice"):
        cli.add_argument(key, type=Path)
    cli.add_argument("--movie", action="store_true")
    args = cli.parse_args()
    output = args.output.resolve()
    programme, frames = perform(args.studio, args.dev, output, Echo(args.voice))
    if args.movie:
        print_movie(programme, frames, output)
