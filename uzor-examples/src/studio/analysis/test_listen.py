"""Deterministic signal checks. Run in a writable scratch directory."""
from pathlib import Path
import unittest
import tempfile
import contextlib
import io
from unittest.mock import patch
import numpy as np
import struct
import listen
import json
from fractions import Fraction


def chunk(key, body):
    return key + struct.pack("<I", len(body)) + body + (b"\0" if len(body) % 2 else b"")


def write(path, x, dry):
    fmt, stride = (3, 8) if dry else (1, 4)
    header = struct.pack("<HHIIHH", fmt, 2, 48000, 48000 * stride, stride, 4 * stride)
    audio = x.astype("<f4") if dry else np.rint(32768 * x).clip(-32768, 32767).astype("<i2")
    path.write_bytes(chunk(b"RIFF", b"WAVE" + chunk(b"fmt ", header) + chunk(b"JUNK", b"12345")
                           + chunk(b"data", audio.tobytes())))


def fixture(root):
    sound = root / "Sound"
    sound.mkdir(parents=True, exist_ok=True)
    t = np.arange(144000) / 48000
    hits = [0, 4788, 17760, 31596, 72000, 81432, 132000]
    drums = np.zeros((len(t), 2))
    drums[hits] = np.array([.50, .40, .25, .625, .55, .50, .35])[:, None]

    def tone(hz, layout):
        return .125 * np.sin(2 * np.pi * hz * t)[:, None] * np.array(layout)

    voices = [drums, tone(93.75, [1, 1]), tone(1500, [1, -1]), tone(12000, [1, 0]), drums * 0]
    for k, x in zip(listen.STEMS, voices):
        write(sound / f"{k}.wav", x, True)
    mix = root / "MIX.wav"
    write(mix, np.sum(voices, axis=0), False)
    return mix, sound, hits


class Measurements(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=Path.cwd())
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_composite_via_cli(self):
        mix, stems, hits = fixture(self.root)
        out = self.root / "Analyze"
        argv = ["listen.py", str(mix), "--bpm", "160", "--stems", str(stems), "--fps", "30", "--out", str(out)]
        with patch("sys.argv", argv), contextlib.redirect_stdout(io.StringIO()):
            listen.main()
        report = json.loads((out / "report.json").read_text(encoding="utf-8"))
        self.assertEqual(len((out / "bars.tsv").read_text().splitlines()), 1 + 2 * 6)
        tracks = report["tracks"]
        for name in ("master", "drums"):
            events = tracks[name]["attacks"]
            self.assertEqual([e["sample"] for e in events], hits)
            self.assertEqual([e["offset_samples"] for e in events], [0, 288, -240, 96, 0, 432, 1500])
            self.assertEqual([e["frame"] for e in events], [s // 1600 for s in hits])
            self.assertEqual([b["attack_count"] for b in tracks[name]["bars"]], [4, 3])
        self.assertEqual(tracks["drums"]["bars"][0]["accents"][0]["sample"], 31596)
        self.assertEqual(tracks["drums"]["summary"]["lr_peak_sample"], [31596, 31596])
        for name, band, side, expected in (("bass", "bass", 0, -21.0721), ("chords", "mid", 1, -21.0721),
                                            ("lead", "air", .5, -24.0824)):
            track = tracks[name]
            summary = track["summary"]
            self.assertEqual(summary["side_fraction"], side)
            self.assertAlmostEqual(summary["rms_dbfs"], expected, places=3)
            self.assertAlmostEqual(summary["bands_dbfs"][band], expected, places=2)
            self.assertEqual(len(track["attacks"]), 1, "no spurious onset at a bar boundary or EOF")
        self.assertEqual(tracks["chords"]["summary"]["lr_corr"], -1)
        self.assertAlmostEqual(tracks["bass"]["summary"]["crest_db"], 3.0103, places=4)
        self.assertIsNone(tracks["fx"]["summary"]["rms_dbfs"])
        self.assertEqual(tracks["fx"]["attacks"], [])
        master = tracks["master"]["summary"]
        total = sum(10 ** (v / 10) for v in master["bands_dbfs"].values())
        self.assertAlmostEqual(10 * np.log10(total), master["rms_dbfs"], places=3)

    def test_rational_clock_and_partial_final_bar(self):
        path = self.root / "short.wav"
        step = Fraction(48000 * 15, 137)
        start = round(step * 48)
        x = np.zeros((start + 2400, 2))
        x[start + 3, 0] = -1
        write(path, x, False)
        result = listen.analyze(path, 137, fps="30000/1001")["tracks"]["master"]
        last = result["bars"][-1]
        self.assertEqual((last["bar"], last["start_sample"], last["end_sample"]), (4, start, len(x)))
        self.assertEqual(last["lr_peak_sample"], [start + 3, None])
        self.assertEqual(result["summary"]["peak_dbfs"], 0)
        event, = result["attacks"]
        self.assertEqual((event["sample"], event["offset_samples"], event["frame"]),
                         (start + 3, 3, (start + 3) * 30000 // (48000 * 1001)))

    def test_bad_inputs_and_silence(self):
        path = self.root / "tiny.wav"
        stems = self.root / "Sound"
        stems.mkdir()
        write(path, np.zeros((1, 2)), False)
        report = listen.analyze(path, 160)["tracks"]["master"]
        self.assertIsNone(report["summary"]["lr_corr"])
        self.assertIsNone(report["summary"]["crest_db"])
        first = stems / "drums.wav"
        write(first, np.zeros((2, 2)), True)
        with self.assertRaisesRegex(ValueError, "samples per channel"):
            listen.analyze(path, 160, stems)
        write(first, np.full((1, 2), np.nan), True)
        with self.assertRaisesRegex(ValueError, "nonfinite"):
            listen.analyze(path, 160, stems)
        with self.assertRaisesRegex(ValueError, "PCM16"):
            listen.analyze(first, 160)
        path.write_bytes(path.read_bytes()[:-1])
        with self.assertRaisesRegex(ValueError, "truncated"):
            listen.analyze(path, 160)


if __name__ == "__main__":
    unittest.main()
