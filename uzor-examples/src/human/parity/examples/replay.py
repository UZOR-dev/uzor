"""Launch only the HUS runner and serve a disposable, synthetic v1 guest."""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
from pulse import Pair

HERE = Path(__file__).resolve().parent
RUN = Path(os.environ["UZOR_BIN"]).resolve(strict=True)
HUS = RUN / "uzor-hus-parity-dev.exe"


def replay(mode, output, clean=False):
    example = HERE / (mode+".json")
    case = json.loads(example.read_text(encoding="utf-8"))
    output = output.resolve()
    if output.exists():
        raise FileExistsError("choose a new output directory")
    output.parent.mkdir(parents=True, exist_ok=True)
    if clean:
        case["b"]["defect"] = "none"
        case["id"] += "_clean"
        example = output.with_suffix(".input.json")
        with example.open("x", encoding="utf-8") as f:
            json.dump(case, f)
    pair = Pair(mode)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(15)
        port = listener.getsockname()[1]
        args = [HUS, "--case", example, "--connect", str(port), "--out", output]
        with subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)) as host:
            try:
                wire, _ = listener.accept()
                wire.settimeout(20)
                with wire, wire.makefile("rb") as stream:
                    for line in stream:
                        req = json.loads(line)
                        reply = pair.command(req)
                        wire.sendall((json.dumps(reply, separators=(",", ":"))+"\n").encode())
            finally:
                pair.close()
                stdout, stderr = host.communicate(timeout=30)
                sys.stderr.buffer.write(stderr)
                sys.stdout.buffer.write(stdout)
    report = json.loads((output / "report.json").read_text(encoding="utf-8"))
    expected = 0 if clean else 1
    if host.returncode != expected:
        raise ValueError(f"expected exit {expected}, got {host.returncode}")
    frames = report["frames"]
    if ([f["t_ms"] for f in frames] != [0, 0, 20, 70] or report["missing"] or
            (not clean and report["first"]["step_id"] != "pulse") or
            report["identity"]["process_id"] == report["hus"]["process_id"]):
        raise ValueError("unexpected evidence")
    def differs(frame):
        if mode == "gui":
            return (output/frame["a"]).read_bytes() != (output/frame["b"]).read_bytes()
        return frame["cells_a"] != frame["cells_b"]
    if [differs(f) for f in frames] != [False,False,not clean,False]:
        raise ValueError("missing or unexpected transient difference")
    summary = {"expected_exit": expected, "expected_first": None if clean else "pulse",
               "verified": True, "scope": report["capabilities"], "recovered_at_ms": 70,
               "repeat": f'python -B "{Path(__file__).resolve()}" {mode} "{output}-repeat"' + (" --clean" if clean else "")}
    (output / "example.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    return host.returncode


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["gui", "terminal"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--clean", action="store_true")
    args = parser.parse_args()
    os.environ.setdefault("MPLCONFIGDIR", str(args.output.resolve().with_suffix(".mpl")))
    try:
        sys.exit(replay(args.mode, args.output, args.clean))
    except Exception as error:
        print(error, file=sys.stderr)
        sys.exit(2)
