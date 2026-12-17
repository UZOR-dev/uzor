"""Compare two Uzor vectorizations of one composited shot, including local errors."""
import argparse
import json
from pathlib import Path
import subprocess as sp


def evaluate(exe, image, dest):
    """Run on a rendered RGB frame. Keep the two SVGs and inspect the closer reconstruction."""
    import numpy as np
    from PIL import Image
    if not (1 <= image.width <= 4096 and 1 <= image.height <= 4096):
        raise ValueError("use a frame up to 4096 by 4096")
    dest.mkdir()
    source = dest / "frame.png"
    rgb = image.convert("RGB")
    rgb.save(source)
    raw = np.asarray(rgb, dtype=np.int16)
    def run(*cmd):
        try:
            r = sp.run([exe, *cmd], stdin=sp.DEVNULL, capture_output=True, timeout=100,
                       creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
        except sp.TimeoutExpired as e:
            raise ValueError("Uzor vectorization timeout") from e
        if r.returncode:
            raise ValueError(f"Uzor vectorization failed with status {r.returncode}")
    variants = []
    for name, options in [
            ("regions", ["--slic", "512", "--min-area", "12"]),
            ("palette", ["--median-cut", "--colors", "64", "--min-area", "4", "--epsilon", "0.28"])]:
        svg = dest / (name + ".svg")
        png = dest / (name + ".png")
        run("parity", source, "-o", svg, "--preview", png, "--cpu", *options)
        with Image.open(png) as preview:
            pixels = np.asarray(preview.convert("RGB"), dtype=np.int16)
        if pixels.shape != raw.shape:
            raise ValueError("vector preview size mismatch")
        delta = np.abs(raw - pixels)
        error = delta.mean(axis=2)
        variants.append(dict(name=name, svg=svg.name, bytes=svg.stat().st_size, preview=png.name,
            sheet=name+"-sheet.png", difference=name+"-diff.png", mae=round(float(error.mean()),4),
            p95=round(float(np.percentile(error,95)),4), fraction_above_24=round(float((error>24).mean()),6)))
    best = min(variants, key=lambda x:(x["mae"], x["p95"], x["bytes"]))
    run("inspect", source, dest / best["svg"], "--dir", dest / "details", "--n", "6")
    report = dict(source=source.name, width=rgb.width, height=rgb.height, candidates=variants,
                  lower_error=best["name"], hotspots="details/crops.json",
                  method="mean absolute RGB error at input size. Review thin strokes and text in the crops.")
    (dest / "parity.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    return report


if __name__ == "__main__":
    from PIL import Image
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("exe",type=Path)
    cli.add_argument("input",type=Path)
    cli.add_argument("out",type=Path)
    args = cli.parse_args()
    with Image.open(args.input,formats=("PNG","JPEG")) as img:
        print(json.dumps(evaluate(args.exe,img,args.out)))
