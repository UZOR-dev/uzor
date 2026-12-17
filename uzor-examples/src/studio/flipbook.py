"""Convert a local animated GIF into a Studio layer or a studio/overlay command value."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess as sp


def layer(source, side=256, fps=10, period=4., x=.71, y=.5, height=.65,
          start=0, end=None, punch=False, key_black=False, mirror=False):
    if not (32 <= side <= 512 and 1 <= fps <= 60 and .25 <= period <= 256):
        raise ValueError("use 32..512 pixels, 1..60 fps and .25..256 beats")
    if not (0 <= x <= 1 and 0 <= y <= 1 and .1 <= height <= 2):
        raise ValueError("use normalized frame coordinates and height .1..2")
    if start < 0 or (end is not None and end <= start):
        raise ValueError("empty frame range")
    if source.stat().st_size > 64 * 1024**2:
        raise ValueError("use a GIF under 64 MiB")
    data = source.read_bytes()
    if data[:6] not in (b"GIF87a", b"GIF89a"):
        raise ValueError("expected an animated GIF")
    stride = side * side + 1024
    limit = min(240, 5600000 // stride)
    flip = "hflip," if mirror else ""
    graph = (f"[0:v]fps={fps},trim=end_frame={limit + 1},format=rgba,{flip}"
             f"scale={side}:{side}:force_original_aspect_ratio=decrease:flags=lanczos,"
             f"pad={side}:{side}:(ow-iw)/2:(oh-ih)/2:color=black@0,split[a][b];"
             "[a]palettegen=reserve_transparent=1[p];[b][p]paletteuse=dither=bayer")
    raw = sp.run(["ffmpeg", "-v", "error", "-nostdin", "-f", "gif", "-ignore_loop", "1",
                  "-i", "pipe:0", "-filter_complex_threads", "1", "-filter_complex", graph,
                  "-pix_fmt", "pal8", "-f", "rawvideo", "pipe:1"], input=data, check=True,
                 stdout=sp.PIPE, timeout=90, creationflags=getattr(sp, "CREATE_NO_WINDOW", 0)).stdout
    if key_black:
        keyed = bytearray(raw)
        for offset in range(0, len(raw), stride):
            for i in range(offset + side*side, offset + stride, 4):
                if max(raw[i:i+3]) <= 18:
                    keyed[i+3] = 0
        raw = bytes(keyed)
    count, leftover = divmod(len(raw), stride)
    if not count or leftover or count > limit:
        raise ValueError(f"expected 1..{limit} complete frames, received {count}. Reduce --fps or --side.")
    value = {"media": {"id": source.stem[:64], "sha256": hashlib.sha256(data).hexdigest(),
                       "side": side, "frames": count, "pal8": base64.b64encode(raw).decode("ascii")},
             "position": [x, y, height], "period": period, "punch": punch, "hidden": False,
             "range": [start, end if end is not None else 4294967295]}
    return value


def bind(score, value):
    return {**score, "flipbook": value["media"],
            "overlay": {k: v for k, v in value.items() if k != "media"}}


def send(dev, pid, value):
    """Use the same revision for the whole upload. The last call commits it."""
    import secrets
    def rpc(method, params):
        response = sp.run([str(dev), "--app", "uzor-studio", "--pid", str(pid),
                           method, json.dumps(params, separators=(",", ":"))],
                          stdin=sp.DEVNULL, capture_output=True, timeout=60,
                          creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
        if not response.stdout:
            raise RuntimeError(response.stderr.decode("utf8", "replace")[:200])
        reply = json.loads(response.stdout)
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]
    rev = rpc("studio-scene", {})["revision"]
    ticket = secrets.token_hex(12)
    def command(name, val):
        return rpc("app-command", {"cmd": {"revision":rev, "id":"studio/overlay"+name, "value":val}})
    meta = value["media"].copy()
    raw = meta.pop("pal8")
    offset = 0
    while offset < len(raw):
        chunk = raw[offset:offset+28000]
        reply = command("/chunk", {"transfer":ticket, "offset":offset, "data":chunk})
        offset += len(chunk)
        if reply.get("transfer") != ticket or reply.get("offset") != offset:
            raise RuntimeError("interrupted layer upload")
    result = command("", {**value, "media":{**meta,"transfer":ticket}})
    return result["revision"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("output", type=Path, help="new score or command value JSON file")
    cli.add_argument("--score", type=Path, help="omit for the app-command value")
    cli.add_argument("--fps", type=int, default=10)
    cli.add_argument("--side", type=int, default=256)
    cli.add_argument("--period", type=float, default=4, help="beats per loop")
    cli.add_argument("--x", type=float, default=.71)
    cli.add_argument("--y", type=float, default=.5)
    cli.add_argument("--height", type=float, default=.65)
    cli.add_argument("--start", type=int, default=0)
    cli.add_argument("--end", type=int)
    cli.add_argument("--punch", action="store_true", help="use the Sound Check freeze and punch cuts")
    cli.add_argument("--key-black", action="store_true", help="key out near-black backgrounds")
    cli.add_argument("--mirror", action="store_true", help="face a duet partner on the left")
    cli.add_argument("--dev", type=Path, help="Uzor Dev executable for a live bind")
    cli.add_argument("--pid", type=int, help="running Studio process")
    options = vars(cli.parse_args())
    output, score = options.pop("output"), options.pop("score")
    dev, pid = options.pop("dev"), options.pop("pid")
    if (dev is None) != (pid is None) or (pid is not None and pid <= 0):
        cli.error("--dev and a positive --pid must be supplied together")
    v = layer(**options)
    body = json.dumps(bind(json.loads(score.read_bytes()), v) if score else v, separators=(",", ":"))
    if len(body) > 8 * 1024**2:
        cli.error("project exceeds 8 MiB, reduce --side")
    with output.open("x", encoding="utf-8") as file:
        file.write(body)
    if dev is not None:
        print(json.dumps({"revision":send(dev,pid,v),"frames":v["media"]["frames"]}))
