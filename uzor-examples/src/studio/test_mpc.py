"""Run with python -B test_mpc.py. All program and WAV fixtures are generated."""
import base64
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import wave

import mpc


class DrumProgram(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.root = self.work / "Content"
        self.root.mkdir()
        self.xpm = self.root / "Test.Drum.xpm"
        self.source = self.work / "original.json"
        self.source.write_text('{"composer":{"song":"test"},"redrum":true}', encoding="utf-8")
        self.notes = [["A "], ["B"], ["C"], ["D", "E"], [""], ["lost"], ["../outside"], ["bad"]]
        for i, name in enumerate(["A ", "B", "C", "D", "E"]):
            with wave.open(str(self.root / f"{name}.WAV"), "wb") as w:
                w.setparams((1, 2, 48000, 0, "NONE", "NONE"))
                w.writeframes(bytes([i, 1]) * 128)
        (self.root / "bad.wav").write_bytes(b"not audio")
        (self.work / "outside.wav").write_bytes((self.root / "B.WAV").read_bytes())
        xml = '<MPCVObject><Program type="Drum"><ProgramName>Test</ProgramName><Instruments>'
        for i, names in enumerate(self.notes, 1):
            xml += f'<Instrument number="{i}"><Layers>'
            for j, name in enumerate(names, 1):
                xml += f'<Layer number="{j}"><SampleName>{name}</SampleName></Layer>'
            xml += "</Layers></Instrument>"
        self.xpm.write_text(xml + "</Instruments></Program></MPCVObject>", encoding="utf-8")
        self.catalog = self.work / "index.json"
        self.catalog.write_bytes(mpc.encoded(mpc.index(self.root)))

    def test_inventory_and_explicit_layers(self):
        listing = json.loads(self.catalog.read_bytes())
        c = listing["counts"]
        self.assertEqual((c["readyInstruments"], c["readyLayers"], c["emptyLayers"]), (4, 5, 1))
        self.assertEqual((c["missingLayers"], c["unsupportedLayers"]), (1, 2))
        score, desc = mpc.bind(self.root, "Test", self.source, ["1", "2", "3", "4:2"], ["4:1"], self.catalog)
        self.assertEqual(score["kit"]["bell"], score["bank"][3]["id"])
        self.assertEqual(score["live"]["kit"], "analog")
        self.assertEqual(score["desk"]["start"], "desk/atelier/pads")
        self.assertIs(score["redrum"], False)
        self.assertEqual(desc["samples"][0]["file"], "A .WAV")
        self.assertEqual(desc["samples"][3]["file"], "E.WAV")
        self.assertNotIn(str(self.work), str(desc))
        for sample, ref in zip(score["bank"], desc["samples"], strict=True):
            self.assertNotIn("wav", ref)
            data = base64.b64decode(sample["wav"], validate=True)
            self.assertEqual(hashlib.sha256(data).hexdigest(), ref["sha256"])
            self.assertEqual(data, (self.root / ref["file"]).read_bytes())
        self.assertEqual(len(score["bank"]), 5)

    def test_unsafe_ambiguous_unavailable_and_changed_inputs_fail(self):
        for slot in ("0", "4", "4:3", "5", "6", "7", "8", "11"):
            with self.subTest(slot=slot), self.assertRaises(ValueError):
                mpc.bind(self.root, "Test", self.source, ["1", "2", "3", slot])
        with self.assertRaises(ValueError):
            mpc.locate(self.root.resolve(), "../Test.Drum.xpm")
        (self.root / "C.WAV").write_bytes((self.root / "B.WAV").read_bytes())
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            mpc.bind(self.root, "Test", self.source, ["1", "2", "3", "4:1"], catalog=self.catalog)
        with self.assertRaises(FileExistsError):
            mpc.write_new(self.root, [(self.source, b"wrong")])
        self.assertTrue(json.loads(self.source.read_bytes())["redrum"])

    def test_xml_and_path_boundaries(self):
        xml = '<!DOCTYPE x [<!ENTITY x SYSTEM "file:///test">]><x>&x;</x>'
        for enc in ("utf-8", "utf-16"):
            with self.assertRaisesRegex(ValueError, "forbidden"):
                mpc.drum_xml(xml.encode(enc))
        for name in ("../escape.wav", r"..\escape.wav", "file:stream", "NUL.wav", r"C:\test.wav"):
            with self.assertRaises(ValueError):
                mpc.leaf(name)


if __name__ == "__main__":
    unittest.main()
