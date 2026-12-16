"""Record a resizable Uzor window using the optional Windows stage helper."""
import argparse
from pathlib import Path
import subprocess as sp
import sys
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--hwnd", type=lambda s: int(s, 0), required=True)
    parser.add_argument("--preview-title", default="", help="Exact title of one directly owned preview")
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--seconds", type=int, default=30)
    parser.add_argument("--helper", type=Path, default=Path(__file__).with_name("uzor-dev-stage.exe"))
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if not (1 <= args.seconds <= 3600 and 1 <= args.fps <= 60):
        parser.error("Use 1 to 3600 seconds and 1 to 60 FPS")
    if not (args.pid > 0 and args.hwnd > 0):
        parser.error("A positive PID and HWND are required")
    if args.o.suffix.lower() != ".mov" or args.o.exists():
        parser.error("Provide a new .mov path")
    target = args.o.resolve()
    command = [str(args.helper.resolve()), str(args.pid), str(args.hwnd), str(args.fps),
               str(args.fps * args.seconds), args.preview_title]
    # Keep the stage's stdout binary all the way to FFmpeg on every PowerShell version.
    with tempfile.TemporaryDirectory(dir=target.parent) as temp:
        output = Path(temp) / "stage.mov"
        with sp.Popen(command, stdout=sp.PIPE, stderr=sp.PIPE, stdin=sp.DEVNULL,
                      creationflags=sp.CREATE_NO_WINDOW) as capture:
            try:
                for line in capture.stderr:
                    sys.stderr.buffer.write(line)
                    if line.startswith(b"stage "):
                        _, w, h = line.split()
                        break
                else:
                    raise SystemExit("The requested window did not deliver a frame")
                encoder = ["ffmpeg", "-v", "error", "-n", "-nostdin", "-f", "rawvideo",
                           "-pixel_format", "bgra", "-video_size", f"{int(w)}x{int(h)}",
                           "-framerate", str(args.fps), "-i", "pipe:0", "-an",
                           "-c:v", "qtrle", "-pix_fmt", "argb", str(output)]
                with sp.Popen(encoder, stdin=capture.stdout, creationflags=sp.CREATE_NO_WINDOW) as ff:
                    capture.stdout.close()
                    for line in capture.stderr:
                        sys.stderr.buffer.write(line)
                    if capture.wait() or ff.wait():
                        raise SystemExit("Recording failed")
            finally:
                if capture.poll() is None:
                    capture.terminate()
        # Windows rename also fails if another writer created this file while recording.
        output.rename(target)


if __name__ == "__main__":
    main()
