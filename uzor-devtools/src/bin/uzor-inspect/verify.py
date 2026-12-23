"""Black-box checks for materialized development binaries. No desktop or real guest input."""
import argparse
import json
from pathlib import Path
from shutil import copyfile
import subprocess


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--inspect", type=Path, required=True)
    parser.add_argument("--guest", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    cases = Path(__file__).resolve().parents[4] / "uzor-framework" / "parity" / "cases"
    results = {}

    def check(key, code, *params):
        dest = args.out / key
        proc = subprocess.run(
            [args.inspect.resolve(), *params, "--out", dest], timeout=180, check=False,
            stdin=subprocess.DEVNULL, capture_output=True,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        report = json.loads((dest / "report.json").read_text(encoding="utf-8"))
        assert proc.returncode == code, (key, proc.stderr, report.get("missing"))
        assert report["status"] == ("pass", "fail", "incomplete")[code]
        assert (dest / "review.html").is_file()
        result = report["cases"][0]
        results[key] = [code, (result.get("first") or {}).get("field")]
        return result

    for key in ["capture_reset", "equal", "reload", "double_effect", "overlay_shield", "shifted_hit", "value_diverges"]:
        code = int(key not in {"capture_reset", "equal", "reload"})
        item = check(key, code, "--guest", args.guest.resolve(), "--case", cases / f"dialog_{key}.json")
        assert item["pixel_pairs"] > 0 and item["events"] > 0
        assert (args.out / key / "overview.png").is_file()
        if key == "shifted_hit":
            assert item["first"]["seq"] == 0 and item["first"]["target"] == "save"
            assert item["first_action"]["field"] == "route.target"
            assert item["hit_changes"] > 0 and all(not v["pixels"]["raw"] for v in item["views"])
        if key == "double_effect":
            assert item["first"]["field"] == "effects.counts.save" and item["first"]["b"] == 2
        if key == "value_diverges":
            assert item["first"]["step_id"] == "commit" and item["first"]["field"] == "state.value"

    def bundle(name, frames):
        dest = args.out / name
        dest.mkdir()
        evidence = {"case_id": "rows", "frames": frames}
        if name == "ref":
            evidence["status"] = "pass"
        (dest / "report.json").write_text(json.dumps(evidence), encoding="utf-8")
        return dest

    def frame(i, a, b):
        return {"seq": i, "step_id": f"s{i}", "t_ms": i * 10, "cells_a": [a], "cells_b": [b]}

    init, done = frame(0, "idle", "idle"), frame(2, "done", "done")
    ref = bundle("ref", [init, frame(1, "busy", "busy"), done])
    loss = bundle("loss", [init, frame(1, "busy", "idle"), done])
    both = bundle("both", [init, frame(1, "idle", "idle"), done])
    assert check("matched", 0, "--input", ref)["cell_pairs"] == 3
    assert check("lost", 1, "--input", loss)["first"]["step_id"] == "s1"
    assert check("shared", 1, "--input", both, "--baseline", ref)["first"]["field"] == "baseline.cells_a"
    unknown = bundle("unknown", [init, frame(1, "busy", "busy"), done])
    assert "Baseline lacks a passing verdict" in check("unverified", 2, "--input", both, "--baseline", unknown)["missing"]
    check("required", 2, "--input", ref, "--require-gpu")
    check("unavailable", 2, "--input", bundle("empty", []))
    check("invalid", 2, "--input", bundle("unsafe", [{"a": "../ref/report.json", "b": "missing.png"}]))

    # Construct recorded comparisons from two existing neutral CPU snapshots.
    # These substituted GPU planes exercise the inspector, not hardware.
    source = args.out / "equal" / "capture"

    def graphics(label, *, changed=False, omit=(), fallback=False, broken=False, seq=1, size=False):
        dest = args.out / f"gpu-{label}"
        dest.mkdir()
        copyfile(source / "step-000.a.png", dest / "old.png")
        copyfile(source / "step-002.a.png", dest / "new.png")
        if size:
            copyfile(args.out / "equal" / "overview.png", dest / "wrong-size.png")
        frames = []
        for i, step in enumerate(["load", "edit", "settle"]):
            gpu = "new.png" if changed and i == 1 else "old.png"
            row = dict(step_id=step, seq=seq if i == 1 else i, t_ms=i * 20,
                       a="old.png", b="old.png", gpu_a=gpu, gpu_b=gpu)
            if i == 1:
                for plane in omit:
                    row.pop(plane)
                if size:
                    row.update(gpu_a="wrong-size.png", gpu_b="wrong-size.png")
                if broken:
                    row["link"] = {"gpu": ["stale", "stale"]}
            frames.append(row)
        report = {"version": 1, "case_id": "shared_gpu", "status": "pass", "frames": frames,
                  "fixture": "Synthetic frame substitution only",
                  "inspection": {"gpu": {"adapter": "synthetic", "device_type": "DiscreteGpu",
                                         "fallback": fallback}}}
        (dest / "report.json").write_text(json.dumps(report), encoding="utf-8")
        (dest / "exploration.json").write_text(json.dumps({"guest_sha256": "ba" * 32}), encoding="utf-8")
        return dest

    prior = graphics("reference")
    current = graphics("shared", changed=True)
    comparison = ["--input", current, "--baseline", prior, "--require-gpu"]
    check("gpu-equal", 0, "--input", prior, "--baseline", prior, "--require-gpu")
    check("gpu-cross-only", 0, "--input", current, "--require-gpu")
    check("gpu-tolerated", 0, *comparison, "--threshold", "255")
    result = check("gpu-regression", 1, *comparison)
    assert result["first"]["field"] == "baseline.gpu_a.pixels" and result["first"]["step_id"] == "edit"
    assert result["preferred"] == 1 and result["selected"] == [0, 1, 2]
    assert [f["field"] for f in result["findings"]] == ["baseline.gpu_a.pixels", "baseline.gpu_b.pixels"]
    diff = result["views"][1]
    assert diff["pixels"]["changed"] == diff["gpu"]["pair"]["changed"] == 0
    assert diff["baseline"]["a"]["changed"] == diff["baseline"]["b"]["changed"] == 0
    assert diff["baseline"]["gpu_a"]["changed"] == diff["baseline"]["gpu_b"]["changed"] > 0
    assert result["views"][2]["baseline"]["gpu_a"]["changed"] == 0
    evidence = args.out / "gpu-regression"
    index = json.loads((evidence / "report.json").read_text(encoding="utf-8"))
    assert index["provenance"]["guest_sha256"] == index["provenance"]["baseline_guest_sha256"] == "ba" * 32
    for side in "ab":
        heat = evidence / diff["baseline"][f"gpu_{side}"]["map"]
        assert heat.is_file() and heat == evidence / result["dir"] / f"frame-0001-regression-gpu-{side}.png"
    for key, patch in [("no-pair", dict(omit=("gpu_a", "gpu_b"))), ("partial", dict(omit=("gpu_b",))),
                       ("fallback", dict(fallback=True)), ("unlinked", dict(broken=True)),
                       ("wrong-seq", dict(seq=2)), ("wrong-size", dict(size=True))]:
        partial = graphics(key, **patch)
        check(f"old-{key}", 2, "--input", prior, "--baseline", partial, "--require-gpu")
        check(f"new-{key}", 2, "--input", partial, "--baseline", prior, "--require-gpu")
    (args.out / "checks.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"{len(results)} checks passed")


if __name__ == "__main__":
    main()
