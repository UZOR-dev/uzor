"""Black-box checks for materialized development binaries. No desktop or real guest input."""
import argparse
import json
from pathlib import Path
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
    (args.out / "checks.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(f"{len(results)} checks passed")


if __name__ == "__main__":
    main()
